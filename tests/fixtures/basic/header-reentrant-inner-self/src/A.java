class B<T> {}

public class A<T> extends B<A<T>.Inner> {
    class Inner {
        Inner next;
    }
}
