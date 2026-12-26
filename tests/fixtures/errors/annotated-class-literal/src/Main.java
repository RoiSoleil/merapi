import java.lang.annotation.ElementType;
import java.lang.annotation.Target;

class Main {
    @Target(ElementType.TYPE_USE)
    @interface A {
    }

    Object simple = @A Object.class;
    Object qualified = @A java.lang.String.class;
    Object primitive = @A int.class;
    Object array = @A Object[].class;
    Object dimension = int @A [].class;
    Object dimensions = String[] @A [].class;
}
