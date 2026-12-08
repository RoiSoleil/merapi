package t;
import java.util.List;
import t.Y.yield;
public class Y {
    interface SAM { void m(Object o); }
    static class yield { }
    void a(yield p) { }
    void b(Object o) {
        SAM s = (yield y) -> { };
        Object c = (yield) o;
        boolean d = o instanceof yield;
        List<yield> l = null;
        for (yield e : new yield[0]) { }
        Y.yield f = null;
    }
}
