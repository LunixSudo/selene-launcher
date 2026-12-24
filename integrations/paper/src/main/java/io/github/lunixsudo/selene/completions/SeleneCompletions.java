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
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Base64;
import java.util.List;
import java.util.concurrent.CancellationException;
import java.util.concurrent.ExecutionException;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.TimeoutException;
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
        var address = System.getenv("SELENE_COMPLETIONS_V1");
        if (address == null) return;

        int port;
        byte[] ticket;
        try {
            var parts = address.split(":", 2);
            if (parts.length != 2) return;
            port = Integer.parseInt(parts[0]);
            ticket = Base64.getUrlDecoder().decode(parts[1]);
            if (port < 1 || port > 65535 || ticket.length != 32) return;
        } catch (IllegalArgumentException ignored) {
            return;
        }

        var connection = new Socket();
        socket = connection;
        worker = Thread.ofPlatform()
                .name("Selene console completions")
                .daemon()
                .start(() -> serve(connection, port, ticket));
    }

    @Override
    public void onDisable() {
        if (worker == null) return;
        worker.interrupt();
        try {
            socket.close();
        } catch (IOException ignored) {
            // The launcher may have closed its side first.
        }
    }

    private void serve(Socket connection, int port, byte[] ticket) {
        try (connection) {
            var local = InetAddress.getByAddress(new byte[] {127, 0, 0, 1});
            connection.connect(new InetSocketAddress(local, port), 3000);
            connection.setTcpNoDelay(true);
            var input = new DataInputStream(new BufferedInputStream(connection.getInputStream()));
            var output = new DataOutputStream(new BufferedOutputStream(connection.getOutputStream()));
            output.write(ticket);
            output.flush();

            while (!Thread.currentThread().isInterrupted()) {
                int length = input.readUnsignedShort();
                if (length > MAX_INPUT) return;
                var request = new byte[length];
                input.readFully(request);
                var line = new String(request, StandardCharsets.UTF_8);
                if (line.chars().anyMatch(Character::isISOControl)) return;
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

    private void respond(String line, DataOutputStream output) throws IOException, InterruptedException {
        var server = getServer();
        var task = server.getScheduler().callSyncMethod(this, () ->
                server.getCommandMap().tabComplete(server.getConsoleSender(), line));
        try {
            var matches = task.get(1200, TimeUnit.MILLISECONDS);
            var labels = encode(matches);
            output.writeShort(labels.size());
            for (var label : labels) {
                output.writeShort(label.length);
                output.write(label);
            }
        } catch (CancellationException | ExecutionException | TimeoutException failure) {
            task.cancel(false);
            output.writeShort(FAILED);
        }
    }

    private static List<byte[]> encode(List<String> matches) {
        if (matches == null) return List.of();
        var labels = new ArrayList<byte[]>();
        int bytes = 0;
        for (var match : matches) {
            if (match == null || match.length() > MAX_LABEL || match.isBlank()
                    || match.chars().anyMatch(Character::isISOControl)) continue;
            var label = match.getBytes(StandardCharsets.UTF_8);
            if (label.length > MAX_LABEL) continue;
            bytes += label.length;
            if (bytes > MAX_BYTES) break;
            labels.add(label);
            if (labels.size() == MAX_RESULTS) break;
        }
        return labels;
    }
}
