import java.util.*;

class E {
    class Foo<X extends Number> { }
    Foo<? extends Missing> a;
    Foo<? super Missing> b;
    List<? extends Missing> c;
    Foo<Missing> d;
}
