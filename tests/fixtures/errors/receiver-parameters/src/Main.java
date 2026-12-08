import java.lang.annotation.ElementType;
import java.lang.annotation.Target;

public class Main {
    void good(Main this) {}

    void wrongType(Object this) {}

    static void inStatic(Main this) {}

    void finalReceiver(final Main this) {}

    void typeAnnotation(@Use Main this) {}

    void unknown(Missing this) {}

    class Inner {
        Inner(Main Main.this) {}

        void outer(Main this) {}
    }

    class Generic<X> {
        <Y> void other(Generic<Y> this) {}

        void raw(Generic this) {}
    }

    void local() {
        class Local {
            Local(Main Main.this) {}
        }
    }
}

class Top {
    Top(Top Top.this) {}
}

@interface Decl {}

@Target(ElementType.TYPE_USE)
@interface Use {}
