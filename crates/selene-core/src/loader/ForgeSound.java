package io.github.lunixsudo.selene;

import java.io.File;
import java.lang.reflect.Proxy;
import java.util.List;
import net.minecraft.launchwrapper.ITweaker;
import net.minecraft.launchwrapper.LaunchClassLoader;

public final class ForgeSound implements ITweaker {
    private static final String RESOURCES = "net.minecraft.client.resources.SimpleReloadableResourceManager";

    @Override
    public void injectIntoClassLoader(LaunchClassLoader loader) {
        try {
            // Forge and Minecraft can have separate Log4j contexts. Use the one
            // that owns the game's resource manager, without bundling Log4j.
            Class<?> logManager = Class.forName("org.apache.logging.log4j.LogManager");
            Object context = logManager.getMethod("getContext", ClassLoader.class, boolean.class)
                    .invoke(null, loader, false);
            Object config = context.getClass().getMethod("getConfiguration").invoke(context);
            Object owner = config.getClass().getMethod("getLoggerConfig", String.class).invoke(config, RESOURCES);
            Object logger = context.getClass().getMethod("getLogger", String.class).invoke(context, RESOURCES);
            Class<?> filter = Class.forName("org.apache.logging.log4j.core.Filter");
            Object neutral = Class.forName("org.apache.logging.log4j.core.Filter$Result").getField("NEUTRAL").get(null);
            Object listener = Proxy.newProxyInstance(filter.getClassLoader(), new Class<?>[] {filter}, (self, method, args) -> {
                switch (method.getName()) {
                    case "equals": return self == args[0];
                    case "hashCode": return System.identityHashCode(self);
                    case "toString": return "Selene sound reload";
                    case "filter":
                        if (Thread.currentThread().getName().equals("Client thread")) SoundReload.waitForSound();
                        break;
                    default: break;
                }
                return neutral;
            });

            // Log4j beta 9 copies the parent's additivity flag to a new child.
            // Keep forwarding messages to the parent if it owns this logger.
            if (!RESOURCES.equals(owner.getClass().getMethod("getName").invoke(owner))) {
                logger.getClass().getMethod("setAdditive", boolean.class).invoke(logger, true);
            }
            logger.getClass().getMethod("addFilter", filter).invoke(logger, listener);
        } catch (ReflectiveOperationException | LinkageError | RuntimeException error) {
            System.err.println("Selene couldn't set up sound reloads on Forge 1.7: " + error.getClass().getSimpleName());
        }
    }

    @Override
    public void acceptOptions(List<String> args, File gameDir, File assetsDir, String profile) {}

    @Override
    public String getLaunchTarget() {
        return "net.minecraft.client.main.Main";
    }

    @Override
    public String[] getLaunchArguments() {
        return new String[0];
    }
}
