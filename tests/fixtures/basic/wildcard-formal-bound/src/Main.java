public class Main {
    interface Failable<E extends Throwable> { void run() throws E; }
    static int all(Failable<? extends Throwable>[] rs) { return rs.length; }
    static int one(Failable<? extends Throwable> r) { return 1; }
    static int both(Failable<?>[] rs, Failable<?> r) { return one(r) + all(rs); }
    static class Box<T extends Number> { }
    static int boxes(Box<? extends Number>[] b) { return b.length; }
    public static void main(String[] args) {
        Failable<?>[] rs = new Failable<?>[2];
        System.out.println(both(rs, () -> { }));
        System.out.println(boxes(new Box<?>[3]));
        Box<? super Integer>[] sup = null;
        Box<? extends Number>[] ext = sup;
        System.out.println(ext == null);
    }
}
