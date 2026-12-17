package q;

public class Sub extends p.Base {
    @interface A {
        int value();
    }

    @A(Sub.super.SK)
    void ann() {
    }

    int m(int x) {
        switch (x) {
            case super.SK:
                return 1;
            case Sub.super.SK:
                return 2;
            default:
                return 0;
        }
    }
}
