package io.github.lunixsudo.selene;

import java.io.File;
import java.lang.reflect.Field;
import java.lang.reflect.Modifier;

public final class ClassicClient {
    public static void main(String[] args) throws ReflectiveOperationException {
        // ModLoader opens its own JAR as a File. LaunchWrapper gives it a jar: URL instead.
        Class<?> game = Class.forName("net.minecraft.client.Minecraft", false, ClassicClient.class.getClassLoader());
        File home = new File(System.getProperty("minecraft.applet.TargetDirectory"));
        Field directory = directoryField(game);
        directory.setAccessible(true);
        directory.set(null, home);

        // These clients only take the player name and session. A third argument can mean a server.
        game.getMethod("main", String[].class).invoke(null, (Object) new String[] { args[0], args[1] });
    }

    private static Field directoryField(Class<?> game) throws NoSuchFieldException {
        // The name changed between builds. Each supported client has one writable static File.
        Field directory = null;
        for (Field field : game.getDeclaredFields()) {
            int flags = field.getModifiers();
            if (field.getType() != File.class || !Modifier.isStatic(flags) || Modifier.isFinal(flags)) continue;
            if (directory != null) throw new NoSuchFieldException("Ambiguous Minecraft directory");
            directory = field;
        }
        if (directory == null) throw new NoSuchFieldException("Missing Minecraft directory");
        return directory;
    }
}
