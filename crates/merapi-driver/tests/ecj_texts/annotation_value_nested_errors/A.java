class A {
    @Out(inner = @In(i2 = 1)) int a;
    @IA({null}) int b;
    @IB(null) int c;
    @IA({1, null}) int d;
    @IAnn({null}) int e;

    @interface In {
        In2 i2();
    }

    @interface In2 {
        int x() default 1;
    }

    @interface Out {
        In inner();
    }

    @interface IA {
        int[] value();
    }

    @interface IB {
        int value();
    }

    @interface IAnn {
        In2[] value();
    }
}
