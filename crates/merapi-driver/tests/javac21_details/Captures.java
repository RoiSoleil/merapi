import java.util.function.*;
class Captures {
    int f;
    static Iterable<String> union(String a, int[] b) {
        return new Iterable<String>() {
            public java.util.Iterator<String> iterator() {
                int c = b.length;
                return new java.util.Iterator<String>() {
                    int i = b.length;
                    public boolean hasNext() { return i < b.length + c; }
                    public String next() {
                        Supplier<String> s = () -> a + b[0] + c + i;
                        return new Object() { public String toString() { return a + i + c; } }.toString() + s.get();
                    }
                };
            }
        };
    }
    Runnable inst(String a) {
        class Loc {
            class Mem { String m() { return a + f; } }
            Object o() { return new Object() { Object p() { return a + new Mem().m(); } }; }
            Object q() { return new Loc(); }
        }
        return new Runnable() {
            public void run() {
                new Loc() { Object z() { return a; } }.z();
                new Runnable() { public void run() { new Loc(); System.out.println(a + f); } }.run();
            }
        };
    }
    static Runnable lam(String a) {
        return () -> new Runnable() {
            public void run() { new Object() { { System.out.println(a); } }; }
        }.run();
    }
    static class Base { Base(Object o) { } }
    static Object ctor(String a) {
        return new Base(new Object() { public String toString() { return a; } }) {
            Object k = new Object() { public String toString() { return a + a; } };
        };
    }
}
