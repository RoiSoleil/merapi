import java.lang.annotation.ElementType;
import java.lang.annotation.Repeatable;
import java.lang.annotation.Target;
import java.util.function.Consumer;

@Repeatable
@interface Foo {}

@interface FooContainer {
    Foo[] value();
}

@Foo @Foo
public class MissingContainer {}

@Target(ElementType.TYPE_USE)
@interface TU {}

class MissingOnVoid {
    @TU @TU void b() {}
}

class MissingOnVar {
    void m() {
        @TU @TU var y = "";
        Consumer<String> c = (@TU @TU var z) -> {};
    }
}
