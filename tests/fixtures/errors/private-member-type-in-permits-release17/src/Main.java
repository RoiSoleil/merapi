sealed class Main permits Main.B, Main.C {
    private static final class B extends Main {}
    private static final class C extends Main {}
}
