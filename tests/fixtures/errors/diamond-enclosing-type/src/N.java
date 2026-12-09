public class N {
    class Outer<X extends Runnable & java.io.Serializable> {
        class Inner<Y> { }
    }

    class Box<Z> {
        Box(Z z) { }
    }

    {
        new Box<>(new Outer<>()) { };
        new Box<>(new Outer<>().new Inner<>()) { };
        new Box<>(new Outer<>().new Inner<String>()) { };
        var x = new Outer<>().new Inner<>();
        String s = x;
    }
}
