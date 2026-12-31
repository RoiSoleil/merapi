import java.lang.annotation.*;
import java.util.function.Consumer;

class FoldingTest {
    void testAnno() {
        @Anno1(s1) var s1 = "";
        @Anno2(s2) var s2 = "";
        @Anno3(s3) var s3 = "";
    }

    void testLambda() {
        Consumer<String> c = (@S(v) var v) -> {};
    }

    @Target({ElementType.TYPE_USE, ElementType.LOCAL_VARIABLE, ElementType.PARAMETER})
    @interface S {
        String value();
    }

    @interface Anno1 {
        String value();
    }

    @interface Anno2 {
        Class<?> value();
    }

    @interface Anno3 {
        Foo value();
    }

    enum Foo {
        A, B;
    }
}
