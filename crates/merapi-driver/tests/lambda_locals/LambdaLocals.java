import java.util.*;
class LambdaLocals {
    record P(Object a, Integer b) { }
    enum E { A, B }
    static int g;
    Integer boxed;
    static void run(Runnable r) { }
    void m(String[] a, List<String> l, Object o, E e, String s) {
        run(() -> { for (String x : a) System.out.println(x); });
        run(() -> { for (String x : l) System.out.println(x); });
        run(() -> { if (o instanceof P(String q, Integer c)) System.out.println(q); });
        run(() -> { synchronized (o) { g++; } });
        run(() -> { try (Scanner c = new Scanner(s)) { c.next(); } });
        run(() -> { try { g++; } finally { g--; } });
        run(() -> { int k = switch (e) { case A -> 1; case B -> { try { yield 2; } finally { g++; } } }; });
        run(() -> { run(() -> { for (String x : a) System.out.println(x); }); });
        run(() -> { new Object() { void z() { for (String x : a) System.out.println(x); } }.z(); });
        run(() -> { String u = s; u += u + g; assert u != null; });
    }
    void p(String s, String t, AutoCloseable r, AutoCloseable q, Object o) {
        run(() -> { switch (s) { case "a": g++; break; case "b": g--; } });
        run(() -> {
            switch (s) {
                case "a":
                    switch (t) { case "x": g++; }
                    break;
                case "b": { switch (t) { case "y": g++; } }
            }
            switch (t) { case "z": g--; }
            int k = switch (s) { case "k" -> 1; default -> 2; };
            switch (t) { case "z": g--; }
            if (g > k) { switch (s) { case "u": g = 1; } }
            for (String x : l) switch (x) { case "v": g++; }
            for (String x : new String[] { switch (s) { case "k" -> t; default -> s; } }) switch (x) { case "v": g++; }
            for (int i = 0; i < switch (s) { case "k" -> 1; default -> 2; }; i += switch (s) { case "k" -> 1; default -> 2; })
                switch (t) { case "v": g++; }
            do switch (t) { case "v": g++; } while (switch (s) { case "k" -> false; default -> false; });
            synchronized (o) { switch (t) { case "v": g++; } }
        });
        run(() -> {
            try (r; q; AutoCloseable c = r) {
                try (q) { g++; switch (s) { case "m": g++; } }
                run(() -> { try (r) { g++; } catch (Exception e) { switch (s) { case "m": g++; } } });
            } catch (Exception e) {
                try (r) { g++; } catch (Exception f) { }
            } finally {
                switch (s) { case "m": g++; }
            }
            try (r) { g++; } catch (Exception e) { }
        });
        switch (s) { case "w": g++; }
        java.util.function.IntSupplier i = () -> switch (s) { case "k" -> 1; default -> 2; };
        g += val(() -> switch (s) { case "k" -> 1; default -> 2; }) + val(() -> switch (t) { case "k" -> 1; default -> 2; });
        run(() -> { java.util.function.IntSupplier j = () -> { switch (s) { case "k": return 1; } return val(() -> switch (t) { case "k" -> 1; default -> 2; }); }; });
    }
    List<String> l = new ArrayList<>();
    java.util.function.IntSupplier f = () -> switch (l.get(0)) { case "k" -> 1; default -> 2; };
    { run(() -> { switch (l.get(0)) { case "k": g++; } }); }
    static int val(java.util.function.IntSupplier i) { return i.getAsInt(); }
    void n(String[] a, List<String> l) {
        for (String x : a) System.out.println(x);
        for (String x : l) System.out.println(x);
    }
}
