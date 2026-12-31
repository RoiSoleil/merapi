@Deprecated(x=1)
class Main extends Main {
    @Deprecated(y=2) int f;

    @Deprecated(z=3) void m(@Deprecated(w=4) int p) {
    }
}

@Deprecated @Deprecated
class Repeated extends Repeated {
}

@Deprecated(x=1) @Deprecated(x=2)
class RepeatedInvalid extends RepeatedInvalid {
}

@interface A {
}

@A @A
class RepeatedCustom extends RepeatedCustom {
}
