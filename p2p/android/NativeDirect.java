package com.bindnet.node.core.direct;

import java.io.IOException;
import java.util.Arrays;
import java.util.concurrent.CompletableFuture;

/** Ensaio da biblioteca numa máquina virtual comum (p2p/android/build.sh check): dois lados neste computador. */
public class NativeDirect {
    static { System.loadLibrary("bindnet_p2p"); }

    static native long open(String stun) throws IOException;
    static native String routes(long h) throws IOException;
    static native boolean connect(long h, String peer, boolean dial) throws IOException;
    static native int read(long h, byte[] buffer, int offset, int length) throws IOException;
    static native void write(long h, byte[] buffer, int offset, int length) throws IOException;
    static native void close(long h);

    static volatile int protectedSockets = 0;

    static synchronized boolean protect(int fd) {
        if (fd > 0) protectedSockets++;
        return true;
    }

    static void check(boolean ok, String what) {
        if (!ok) throw new AssertionError(what);
        System.out.println("ok: " + what);
    }

    static boolean fails(long h) {
        try { routes(h); return false; } catch (IOException expected) { return true; }
    }

    public static void main(String[] args) throws Exception {
        long a = open(""), b = open("");
        String forB = routes(a), forA = routes(b);
        check(protectedSockets >= 2 && forA.contains("certificate"), "cada socket passa por protect");
        var other = CompletableFuture.supplyAsync(() -> { try { return connect(b, forB, false); } catch (IOException e) { return false; } });
        check(connect(a, forA, true) && other.get(), "os dois ligam-se");
        byte[] data = new byte[3_000_000], got = new byte[data.length];
        for (int i = 0; i < data.length; i++) data[i] = (byte) (i * 31 + i / 977);
        var reading = CompletableFuture.supplyAsync(() -> {
            int at = 0;
            try { while (at < got.length) { int n = read(b, got, at, got.length - at); if (n < 0) break; at += n; } } catch (IOException e) { return -1; }
            return at;
        });
        write(a, data, 0, data.length);
        check(reading.get() == data.length && Arrays.equals(data, got), "chega tudo por ordem");
        var stuck = CompletableFuture.supplyAsync(() -> { try { return read(a, new byte[10], 0, 10); } catch (IOException e) { return -2; } });
        Thread.sleep(200);
        check(!stuck.isDone(), "ler espera");
        close(a);
        check(stuck.get() == -1, "fechar acorda quem lê");
        check(read(b, new byte[10], 0, 10) == -1, "o outro lado também acaba");
        check(fails(a) && fails(12345), "um canal fechado dá erro");
        close(b);
        close(b);
        long c = open("");
        routes(c);
        check(!connect(c, "{\"round\":1}", true), "ROUTES inválido não liga");
        close(c);
    }
}
