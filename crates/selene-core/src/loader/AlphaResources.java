package io.github.lunixsudo.selene;

import java.io.ByteArrayInputStream;
import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.net.CacheRequest;
import java.net.CacheResponse;
import java.net.ResponseCache;
import java.net.URI;
import java.net.URLConnection;
import java.nio.charset.StandardCharsets;
import java.nio.file.FileVisitOption;
import java.nio.file.FileVisitResult;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.nio.file.SimpleFileVisitor;
import java.nio.file.attribute.BasicFileAttributes;
import java.util.Collections;
import java.util.EnumSet;
import java.util.List;
import java.util.Map;
import java.util.regex.Pattern;

public final class AlphaResources extends ResponseCache {
    // These clients skip their local sounds if the old URL returns an empty page.
    private static final URI LIST = URI.create("http://www.minecraft.net/resources/");
    private final Path root;

    private AlphaResources(Path root) {
        this.root = root;
    }

    public static void main(String[] args) throws ReflectiveOperationException {
        for (int i = 0; i + 1 < args.length; i++) {
            if (!"--assetsDir".equals(args[i])) continue;
            Path dir = Paths.get(args[i + 1]).toAbsolutePath().normalize();
            if (getDefault() == null && dir.startsWith(Paths.get("").toAbsolutePath())
                    && dir.endsWith("resources")) {
                setDefault(new AlphaResources(dir));
            }
            break;
        }
        Class<?> wrapper = Class.forName("net.minecraft.launchwrapper.Launch");
        wrapper.getMethod("main", String[].class).invoke(null, (Object) args);
    }

    @Override
    public CacheResponse get(URI uri, String method, Map<String, List<String>> headers) {
        if (!LIST.equals(uri) || !"GET".equals(method)) return null;
        if (getDefault() == this) setDefault(null);
        return new Index(root);
    }

    @Override
    public CacheRequest put(URI uri, URLConnection connection) {
        return null;
    }

    private static final class Index extends CacheResponse {
        private final Path root;

        Index(Path root) {
            this.root = root;
        }

        @Override
        public Map<String, List<String>> getHeaders() {
            return Collections.singletonMap(null, Collections.singletonList("HTTP/1.1 200 OK"));
        }

        @Override
        public InputStream getBody() {
            Sounds sounds = new Sounds(root);
            try {
                Files.walkFileTree(root, EnumSet.noneOf(FileVisitOption.class), 4, sounds);
            } catch (IOException ignored) {
                // Return the entries we found. A cache miss would send the client to the old site.
            }
            return new ByteArrayInputStream(sounds.index.toString().getBytes(StandardCharsets.US_ASCII));
        }
    }

    private static final class Sounds extends SimpleFileVisitor<Path> {
        private static final Pattern NAME = Pattern.compile("[a-zA-Z0-9_ -]{1,100}");
        private static final Pattern FILE = Pattern.compile("[a-zA-Z0-9_ -]{1,100}\\.(ogg|mus)");
        private final Path root;
        private final StringBuilder index = new StringBuilder();
        private int remaining = 4096;

        Sounds(Path root) {
            this.root = root;
        }

        @Override
        public FileVisitResult preVisitDirectory(Path dir, BasicFileAttributes attrs) {
            if (--remaining < 0) return FileVisitResult.TERMINATE;
            if (attrs.isOther() || attrs.isSymbolicLink()) return FileVisitResult.SKIP_SUBTREE;
            if (dir.equals(root)) return FileVisitResult.CONTINUE;
            String name = dir.getFileName().toString();
            if (dir.getParent().equals(root)) {
                switch (name) {
                    case "sound":
                    case "newsound":
                    case "music":
                    case "newmusic":
                    case "streaming":
                        return FileVisitResult.CONTINUE;
                    default:
                        return FileVisitResult.SKIP_SUBTREE;
                }
            }
            return NAME.matcher(name).matches() ? FileVisitResult.CONTINUE : FileVisitResult.SKIP_SUBTREE;
        }

        @Override
        public FileVisitResult visitFile(Path file, BasicFileAttributes attrs) {
            if (--remaining < 0) return FileVisitResult.TERMINATE;
            long size = attrs.size();
            if (attrs.isRegularFile() && !attrs.isOther() && !attrs.isSymbolicLink()
                    && !file.getParent().equals(root) && size > 0 && size <= Integer.MAX_VALUE
                    && FILE.matcher(file.getFileName().toString()).matches()) {
                // The old list uses path, size and timestamp. Use the actual size to keep player overrides.
                String name = root.relativize(file).toString().replace(File.separatorChar, '/');
                index.append(name).append(',').append(size).append(",0\n");
            }
            return FileVisitResult.CONTINUE;
        }

        @Override
        public FileVisitResult visitFileFailed(Path file, IOException error) {
            return --remaining < 0 ? FileVisitResult.TERMINATE : FileVisitResult.CONTINUE;
        }
    }
}
