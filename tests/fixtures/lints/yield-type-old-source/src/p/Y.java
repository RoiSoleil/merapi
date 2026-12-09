package p;

import p.Y.yield;

public class Y {
    class yield {
    }

    yield f;

    Y.yield g;

    void m() {
        Y.yield a = new Y.yield();
        Object b = new yield();
        java.util.List<yield> c = null;
    }
}
