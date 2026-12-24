import java.util.function.Supplier;

class Main {
    class Inner {
    }

    int value;
    Supplier<Object> a = this.Inner::new;
    Supplier<Object> b = value::new;
    Supplier<Object> c = Main.value::new;
}
