import java.lang.annotation.ElementType;
import java.lang.annotation.Repeatable;
import java.lang.annotation.Target;
import java.util.ArrayList;
import java.util.List;

public class Main {
    @Target(ElementType.TYPE_USE)
    @interface T {}

    @Target(ElementType.TYPE)
    @interface D {}

    @Target(ElementType.TYPE_USE)
    @interface V {
        int value();
    }

    @Target(ElementType.TYPE_USE)
    @Repeatable(RC.class)
    @interface R {
        int value();
    }

    @Target(ElementType.METHOD)
    @interface RC {
        R[] value();
    }

    List<@T @T String> field;

    <X> X id(X x) {
        return x;
    }

    void test(Object o) {
        Object a = new @T @T Object();
        Object b = new @D Object();
        Object c = new @V Object();
        String[] d = new String @T @T [3];
        String[][] e = new String[1] @D [];
        Object f = (@T @T Object) o;
        boolean g = o instanceof @D String;
        Object h = this.<@T @T String>id("x");
        List<String> i = new ArrayList<@D String>();
        int j = (@R(1) @R(2) int) 0;
        Object k = (@T Object) o;
    }

    class Inner<@T @T K> {}

    <@T @T M> void method() {}
}
