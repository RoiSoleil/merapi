import java.util.*;
import java.util.function.*;

class R<T> {
    class Inner1 { }
    class Mid { class Deep { } }

    interface NumFn<N extends Number> { N f(N t); }
    <X> void run(NumFn<? extends X> f) { }

    static <A> A id(A a) { return a; }

    void m(Inner1 in, List<Inner1> list) {
        R<T>.Inner1 a = id(in);
        R<T>.Inner1 b = list.get(0);
        R<T>.Inner1 c = new Inner1();
        Inner1 d = id(new Inner1());
        Supplier<R<T>.Inner1> s = Inner1::new;
        R<T>.Mid.Deep e = new Mid().new Deep();
        run((Integer i) -> i);
        R.Inner1 raw = in;
        R<T>.Inner1 f = raw;
        R.Mid.Deep rd = e;
        R<T>.Mid.Deep g = rd;
    }
}
