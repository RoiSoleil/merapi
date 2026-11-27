package util;

public class Counter {
    private int n;
    public Counter incr() { n++; return this; }
    public int value() { return n; }
}
