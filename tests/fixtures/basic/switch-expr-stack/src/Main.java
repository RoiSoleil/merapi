public class Main {
    static class Foo {
        final int v;
        Foo(int v) { this.v = v; }
    }
    static int f() throws Exception { return 7; }
    static <T extends Runnable> String g(T t) { return t.toString() + t.hashCode(); }
    static Foo mk(int x) {
        return new Foo(switch (x) {
            case 1 -> {
                try { yield f(); } catch (Exception e) { yield 0; }
            }
            default -> 1;
        });
    }
    static int idx(int[] arr, int x) {
        return arr[switch (x) {
            case 1 -> {
                try { yield (int) f() - 7; } catch (Exception e) { yield 0; }
            }
            default -> 1;
        }];
    }
    static int sideEffects = 0;
    static int next() { return ++sideEffects; }
    static boolean prim(Object o, long l) {
        boolean a = next() > 0;
        return a && o instanceof Integer;
    }
    public static void main(String[] args) {
        System.out.println(mk(1).v + " " + mk(2).v);
        System.out.println(idx(new int[] {5, 6}, 1) + " " + idx(new int[] {5, 6}, 2));
        Runnable r = new Runnable() { public void run() {} public String toString() { return "R"; } public int hashCode() { return 3; } };
        System.out.println(g(r));
        System.out.println(prim(1, 2L) + " " + sideEffects);
    }
}
