import java.lang.annotation.ElementType;
import java.lang.annotation.Target;

public class Main {
    void declaration(@Decl Main this) {}

    void typeUse(@Use Main this) {}
}

@interface Decl {}

@Target(ElementType.TYPE_USE)
@interface Use {}
