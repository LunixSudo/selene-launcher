package net.minecraft.launchwrapper;

import java.io.File;
import java.util.List;

// Only the signatures used to compile ForgeSound. The game supplies LaunchWrapper.
public interface ITweaker {
    void acceptOptions(List<String> args, File gameDir, File assetsDir, String profile);
    void injectIntoClassLoader(LaunchClassLoader loader);
    String getLaunchTarget();
    String[] getLaunchArguments();
}
