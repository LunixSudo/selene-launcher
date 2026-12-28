package paulscode.sound;

import java.util.concurrent.CountDownLatch;

// Keep the worker in the constructor while the test asks for a resource reload.
public final class SoundSystem {
    public static final CountDownLatch STARTING = new CountDownLatch(1);
    public static final CountDownLatch READY = new CountDownLatch(1);

    public SoundSystem() {
        STARTING.countDown();
        try {
            READY.await();
        } catch (InterruptedException interrupted) {
            Thread.currentThread().interrupt();
        }
    }
}
