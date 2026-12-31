import java.lang.annotation.*;

@interface Ann {
    int value();
}

@Target(ElementType.TYPE_USE)
@interface TU {
    int value();
}

class A {
    @Ann(K) int f;
    static final int K = 1;

    Runnable r = () -> { @Ann(K) int x = 0; System.out.println(x); };

    {
        @Ann(K) int y = 0;
        System.out.println(y);
    }

    java.util.List<@TU(K) String> g;
}
