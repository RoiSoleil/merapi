class Main {
    sealed interface S1 permits C1 {}
    class C1 {}

    sealed interface S2 permits R2 {}
    record R2() {}

    sealed interface S3 permits E3 {}
    enum E3 {}

    sealed interface S4 permits I4 {}
    interface I4 {}
}
