public class M {
    interface R extends Runnable, java.io.Serializable { }
    class Outer<X extends Runnable & java.io.Serializable> {
        class Inner<Y> { }
    }

    void m(Outer<R> o, Outer<?> w) {
        String a = new Outer<R>().new Inner<>();
        String b = o.new Inner<>();
        String c = w.new Inner<>();
        String d = new Outer<>().new Inner<String>();
    }
}
