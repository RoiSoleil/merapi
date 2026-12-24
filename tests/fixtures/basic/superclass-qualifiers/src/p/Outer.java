package p;
public class Outer<T> {
    public T v;
    public class Inner { public T get() { return v; } }
    public class Gen<Z> { public Gen(Z z) { } }
}
