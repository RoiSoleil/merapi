import java.util.function.*;

class W<T> {
    class Inner1 {}
    W.Inner1 raw;
    W<T>.Inner1 a = raw;
    Supplier<W<T>.Inner1> s3 = W.Inner1::new;
    Supplier<W<T>.Inner1> s4 = () -> raw;
}
