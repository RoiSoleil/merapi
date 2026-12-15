class W implements Cloneable, AutoCloseable {
    public void close() {}
    Double d = 1.0;
    double e = d;
    Float f = 2f;
    Runnable r = () -> {};
    String s = "a" + d;
    Object v = (Void) null;
}
