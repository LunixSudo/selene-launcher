package io.github.lunixsudo.selene;

import java.util.Arrays;
import java.util.Map;
import java.util.logging.Filter;
import java.util.logging.LogRecord;
import java.util.logging.Logger;

public final class SoundReload implements Filter {
    private static final Logger CLIENT = Logger.getLogger("Minecraft-Client");

    public static void main(String[] args) throws ReflectiveOperationException {
        if (args.length == 0 || !("net.minecraft.client.main.Main".equals(args[0])
                || "net.minecraft.launchwrapper.Launch".equals(args[0]))) {
            throw new IllegalArgumentException("Expected a Minecraft 1.6 client");
        }
        if (CLIENT.getFilter() == null) CLIENT.setFilter(new SoundReload());
        Class<?> game = Class.forName(args[0]);
        game.getMethod("main", String[].class).invoke(null, (Object) Arrays.copyOfRange(args, 1, args.length));
    }

    @Override
    public boolean isLoggable(LogRecord record) {
        // In 1.6 the client logs this just before it closes OpenAL. A second reload
        // can arrive before the first sound worker has published its context.
        String message = record.getMessage();
        if (message != null && message.startsWith("Reloading ResourceManager: ")
                && Thread.currentThread().getName().equals("Minecraft main thread")) {
            waitForSound();
        }
        return true;
    }

    static void waitForSound() {
        Map<Thread, StackTraceElement[]> traces;
        try {
            traces = Thread.getAllStackTraces();
        } catch (SecurityException denied) {
            return;
        }
        for (Map.Entry<Thread, StackTraceElement[]> entry : traces.entrySet()) {
            Thread worker = entry.getKey();
            if (worker == Thread.currentThread()) continue;
            for (StackTraceElement frame : entry.getValue()) {
                if (frame.getClassName().equals("paulscode.sound.SoundSystem")
                        && frame.getMethodName().equals("<init>")) {
                    // A broken audio driver must not hold up the game indefinitely.
                    try {
                        worker.join(3000);
                    } catch (InterruptedException interrupted) {
                        Thread.currentThread().interrupt();
                    }
                    return;
                }
            }
        }
    }
}
