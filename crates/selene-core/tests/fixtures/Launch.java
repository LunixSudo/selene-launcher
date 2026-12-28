package net.minecraft.launchwrapper;

import java.net.CacheResponse;
import java.net.ResponseCache;
import java.net.URI;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;
import java.util.Map;
import java.util.concurrent.FutureTask;
import java.util.concurrent.TimeUnit;
import java.util.logging.Filter;
import java.util.logging.Level;
import java.util.logging.LogRecord;
import java.util.logging.Logger;
import paulscode.sound.SoundSystem;

// Stand in for LaunchWrapper so this test never needs a Minecraft download.
public final class Launch {
    public static void main(String[] args) throws Exception {
        if (Arrays.equals(args, new String[] {"--tweakClass", "Example"})) {
            checkReload();
            return;
        }
        if (Arrays.equals(args, new String[] {"--assetsDir", "../resources"})) {
            if (ResponseCache.getDefault() != null) throw new AssertionError("Unexpected cache outside the instance");
            return;
        }
        if (!Arrays.equals(args, new String[] {"Player", "0", "--assetsDir", "Test instance/resources"})) {
            throw new AssertionError("The launcher arguments changed");
        }
        URI list = URI.create("http://www.minecraft.net/resources/");
        ResponseCache cache = ResponseCache.getDefault();
        Map<String, List<String>> headers = Collections.emptyMap();
        if (cache.get(list.resolve("extra"), "GET", headers) != null
                || cache.get(list.resolve("?other"), "GET", headers) != null
                || cache.get(list, "POST", headers) != null) {
            throw new AssertionError("Only the resource list should come from disk");
        }

        CacheResponse response = cache.get(list, "GET", headers);
        if (ResponseCache.getDefault() != null) throw new AssertionError("The cache stayed installed");
        String body = new String(response.getBody().readAllBytes(), StandardCharsets.US_ASCII);
        List<String> rows = Arrays.asList(body.split("\n"));
        if (rows.size() != 2 || !rows.contains("sound/step/grass1.ogg,4,0")
                || !rows.contains("newsound/random/wood click.ogg,6,0")) {
            throw new AssertionError("Unexpected resource list\n" + body);
        }
    }

    private static void checkReload() throws Exception {
        // A slow console can keep the logger busy after the sound worker has finished.
        Filter filter = Logger.getLogger("Minecraft-Client").getFilter();
        if (filter == null) throw new AssertionError("Missing sound filter");
        LogRecord message = new LogRecord(Level.INFO, "Reloading ResourceManager: Default");
        Thread worker = new Thread(SoundSystem::new);
        worker.setDaemon(true);
        worker.start();
        if (!SoundSystem.STARTING.await(5, TimeUnit.SECONDS)) throw new AssertionError("No sound worker");
        FutureTask<Boolean> reload = new FutureTask<>(() -> filter.isLoggable(message) && !worker.isAlive());
        Thread client = new Thread(reload, "Minecraft main thread");
        client.setDaemon(true);
        client.start();
        try {
            long end = System.nanoTime() + TimeUnit.SECONDS.toNanos(10);
            while (client.isAlive() && client.getState() != Thread.State.TIMED_WAITING && System.nanoTime() < end) {
                Thread.sleep(1);
            }
            if (client.getState() != Thread.State.TIMED_WAITING) throw new AssertionError("Reload started too soon");
        } finally {
            SoundSystem.READY.countDown();
        }
        if (!reload.get(10, TimeUnit.SECONDS)) throw new AssertionError("Reload before sound was ready");
    }
}
