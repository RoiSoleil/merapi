class Main {
    private static class PrivateCls {}

    public static class PublicCls extends PrivateCls {}

    public void m(PrivateCls p) {}
}

class Other {
    public void test(Box<Main.PublicCls> obj, Main outer) {
        outer.m(obj.get());
    }

    public static class Box<T> {
        public T get() {
            return null;
        }
    }
}
