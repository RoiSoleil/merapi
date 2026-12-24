import java.util.*;
class ForeachEnd {
    void a(Map<String, List<String>> m, Object e) {
        for (Map.Entry<String, List<String>> en : m.entrySet())
            if (en.getKey().equals(e))
                for (String h : en.getValue())
                    try {
                        g(1);
                    } catch (RuntimeException x) {
                        throw x;
                    } catch (Exception x) {
                        System.out.println("x" + x.getMessage());
                    }
    }
    void b(List<String> l) {
        for (String h : l)
            try {
                g(1);
            } catch (Exception x) {
                g(2);
            }
    }
    void b2(List<String> l) {
        for (String h : l) try {
                g(1);
            }
            catch (Exception x) {
                g(2);
            }
    }
    void c(List<String> l, boolean b) {
        for (String k : l)
            if (b)
                for (String h : l)
                    g(3);
    }
    void d(List<String> l, boolean b) {
        for (String k : l)
            for (String h : l)
                try {
                    g(1);
                } catch (Exception x) {
                    g(2);
                }
    }
    static void g(int i) { }
    void f1(List<String> l) {
        for (String s : l)
            synchronized (s) {
                g(1);
            }
    }
    void f2(List<Integer> l) {
        for (int i : l)
            switch (i) {
                case 1:
                    g(1);
                    break;
                default:
                    g(2);
            }
    }
    void f3(List<Integer> l) {
        for (int i : l)
            try {
                g(i);
            } finally {
                g(3);
            }
    }
    void f4(List<Integer> l) {
        for (int i : l)
            try (java.io.StringReader r = new java.io.StringReader("")) {
                g(i);
            }
    }
    int e(List<Integer> l) {
        int k = 0;
        for (int i : l)
            k += switch (i) {
                case 1 -> 2;
                default -> {
                    g(1);
                    yield 3;
                }
            };
        for (int i : l)
            label:
            while (i > 0) {
                i--;
                if (i == 2)
                    break label;
            }
        for (int i : l)
            switch (i) {
                case 1 -> g(1);
                case 2 -> {
                    g(1);
                }
                default -> {
                }
            }
        return k;
    }
}
