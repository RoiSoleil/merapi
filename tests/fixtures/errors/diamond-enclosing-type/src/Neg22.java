public class Neg22  {

    class Outer<X extends Runnable & java.io.Serializable> {
        class Inner<Y> { }
    }

    class Box<Z> {
        Box(Z z) { }
    }

    {
        new Box<>(new Outer<>().new Inner<>()) { };
    }
}
