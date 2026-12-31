import java.lang.annotation.ElementType;
import java.lang.annotation.Repeatable;
import java.lang.annotation.Target;
import java.util.function.Consumer;

@Repeatable(UniqueContainer.class)
@Target(ElementType.TYPE_USE)
@interface UniqueRep {}

@Target(ElementType.TYPE_USE)
@interface UniqueContainer {
    UniqueRep[] value();
}

class NotApplicable {
    @UniqueRep @UniqueRep void d() {}

    void m() {
        @UniqueRep @UniqueRep var y = "";
        Consumer<String> c = (@UniqueRep @UniqueRep var z) -> {};
    }
}
