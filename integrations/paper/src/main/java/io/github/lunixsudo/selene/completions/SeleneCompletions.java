package io.github.lunixsudo.selene.completions;

import java.io.BufferedInputStream;
import java.io.BufferedOutputStream;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.EOFException;
import java.io.IOException;
import java.net.InetAddress;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Base64;
import java.util.Collections;
import java.util.List;
import java.util.concurrent.CancellationException;
import java.util.concurrent.ExecutionException;
import java.util.concurrent.Future;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.TimeoutException;
import org.bukkit.Server;
import org.bukkit.command.CommandMap;
import org.bukkit.command.PluginCommand;
import org.bukkit.plugin.java.JavaPlugin;

public final class SeleneCompletions extends JavaPlugin {
    private static final int MAX_INPUT = 4096;
    private static final int MAX_RESULTS = 512;
    private static final int MAX_LABEL = 1024;
    private static final int MAX_BYTES = 64 * 1024;
    private static final int FAILED = 0xffff;

    private Socket socket;
    private Thread worker;

    @Override
    public void onEnable() {
        String address = System.getenv("SELENE_COMPLETIONS_V1");
        if (address == null) return;

        int port;
        byte[] ticket;
        try {
            String[] parts = address.split(":", 2);
            if (parts.length != 2) return;
            port = Integer.parseInt(parts[0]);
            ticket = Base64.getUrlDecoder().decode(parts[1]);
            if (port < 1 || port > 65535 || ticket.length != 32) return;
        } catch (IllegalArgumentException ignored) {
            return;
        }

        Socket connection = new Socket();
        socket = connection;
        worker = new Thread(() -> serve(connection, port, ticket), "Selene console completions");
        worker.setDaemon(true);
        worker.start();
    }

    @Override
    public void onDisable() {
        if (worker == null) return;
        worker.interrupt();
        try {
            socket.close();
        } catch (IOException ignored) {
            // Selene may have closed its end first.
        }
    }

    private void serve(Socket connection, int port, byte[] ticket) {
        try (Socket peer = connection) {
            InetAddress local = InetAddress.getByAddress(new byte[] {127, 0, 0, 1});
            peer.connect(new InetSocketAddress(local, port), 3000);
            peer.setTcpNoDelay(true);
            DataInputStream input = new DataInputStream(new BufferedInputStream(peer.getInputStream()));
            DataOutputStream output = new DataOutputStream(new BufferedOutputStream(peer.getOutputStream()));
            output.write(ticket);
            output.flush();

            while (!Thread.currentThread().isInterrupted()) {
                int length = input.readUnsignedShort();
                if (length > MAX_INPUT) return;
                byte[] request = new byte[length];
                input.readFully(request);
                String line = StandardCharsets.UTF_8.newDecoder().decode(ByteBuffer.wrap(request)).toString();
                if (line.codePoints().anyMatch(SeleneCompletions::invalidCharacter)) return;
                respond(line, output);
                output.flush();
            }
        } catch (InterruptedException stopped) {
            Thread.currentThread().interrupt();
        } catch (EOFException ignored) {
            // The launcher closed the session.
        } catch (IOException failure) {
            if (!Thread.currentThread().isInterrupted()) {
                getLogger().warning("Console completion is unavailable for this session.");
            }
        }
    }

    private static List<String> suggest(Server server, String line) {
        CommandMap commands;
        try {
            commands = server.getCommandMap();
        } catch (NoSuchMethodError unavailable) {
            // Older Bukkit APIs, including Paper 1.7.10, expose plugin commands one at a
            // time.
            String[] parts = line.split(" ", -1);
            if (parts.length < 2) return Collections.emptyList();
            PluginCommand command = server.getPluginCommand(parts[0]);
            if (command == null) return Collections.emptyList();
            String[] args = Arrays.copyOfRange(parts, 1, parts.length);
            return command.tabComplete(server.getConsoleSender(), parts[0], args);
        }
        return commands.tabComplete(server.getConsoleSender(), line);
    }

    private void respond(String line, DataOutputStream output) throws IOException, InterruptedException {
        Server server = getServer();
        Future<List<String>> task = server.getScheduler().callSyncMethod(this, () -> suggest(server, line));
        try {
            List<String> matches = task.get(1200, TimeUnit.MILLISECONDS);
            List<byte[]> labels = encode(matches);
            output.writeShort(labels.size());
            for (byte[] label : labels) {
                output.writeShort(label.length);
                output.write(label);
            }
        } catch (CancellationException | ExecutionException | TimeoutException failure) {
            task.cancel(false);
            output.writeShort(FAILED);
        }
    }

    private static boolean invalidCharacter(int cp) {
        return Character.isISOControl(cp) || cp == 0x2028 || cp == 0x2029
                || (cp >= Character.MIN_SURROGATE && cp <= Character.MAX_SURROGATE);
    }

    private static boolean space(int cp) {
        return Character.isWhitespace(cp) || Character.isSpaceChar(cp) || cp == 0xfeff;
    }

    private static List<byte[]> encode(List<String> matches) {
        if (matches == null) return Collections.emptyList();
        List<byte[]> labels = new ArrayList<>();
        int bytes = 0;
        for (String match : matches) {
            if (match == null || match.length() > MAX_LABEL || match.chars().allMatch(SeleneCompletions::space)
                    || match.codePoints().anyMatch(SeleneCompletions::invalidCharacter)) continue;
            byte[] label = match.getBytes(StandardCharsets.UTF_8);
            if (label.length > MAX_LABEL) continue;
            bytes += label.length;
            if (bytes > MAX_BYTES) break;
            labels.add(label);
            if (labels.size() == MAX_RESULTS) break;
        }
        return labels;
    }
}
