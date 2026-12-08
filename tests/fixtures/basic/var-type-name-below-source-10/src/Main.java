import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.Callable;

class var extends Exception {
    int n = 1;
}

class Box<var> {
    var value;
}

interface Holder {
    @interface var {}
}

public class Main {
    static var f;
    static var[] fa, fb;
    static List<var> l = new ArrayList<>();

    static var make(var p, var... ps) throws var {
        var x = new var();
        var y, z;
        var[] arr = new var[1];
        var a2[] = null;
        for (var e : new var[0]) {
            l.add(e);
        }
        for (var[] e : new var[0][]) {
            l.add(e[0]);
        }
        Object o = (var) null;
        boolean b = o instanceof var;
        try (AutoCloseable var = null) {
        } catch (Exception e) {
        }
        try {
            throw x;
        } catch (var e) {
            l.add(e);
        }
        Class<?> c = var.class;
        Callable<var> r = var::new;
        Object q = Main.<var>id(null);
        for (var i = null, j = null; ; ) {
            break;
        }
        arr[0] = x;
        return arr[0];
    }

    static <T> T id(T t) {
        return t;
    }

    static <T extends var> int g(T t) {
        return t.n;
    }

    static class In extends var {}

    public static void main(String[] args) throws Exception {
        System.out.println(g(make(null)) + g(new In()) + l.size());
    }
}
