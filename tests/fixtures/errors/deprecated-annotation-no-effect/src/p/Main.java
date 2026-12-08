package p;

import java.util.function.IntConsumer;

class Main implements AutoCloseable {
    void foo(@Deprecated int p, Other o) {
        @Deprecated int l;
        @Deprecated String s = o.old;
        try (@Deprecated Main r = new Main()) {
        } catch (@Deprecated Exception e) {
        }
        for (@Deprecated int i : new int[0]) {
        }
        IntConsumer c = (@Deprecated int x) -> {};
    }

    @Override
    public void close() throws Exception {
        @SuppressWarnings("deprecation")
        @Deprecated int x;
    }
}

class Other {
    @Deprecated String old;
}
