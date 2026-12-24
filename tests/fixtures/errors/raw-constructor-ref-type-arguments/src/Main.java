import java.util.function.*;

class Main {
    static class Foo<X> { Foo() { } <Z> Foo(Z z) { } }
    static class Bar { Bar() { } <Z> Bar(Z z) { } }

    Supplier<Foo<String>> a = Foo::<Number>new;
    Supplier<Foo<String>> b = Foo::new;
    Supplier<Foo<String>> c = Foo<String>::<Number>new;
    Function<Integer, Foo<String>> d = Foo::<Integer>new;
    Function<Integer, Bar> e = Bar::<Integer>new;
}
