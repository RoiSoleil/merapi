@Deprecated(forRemoval = true) class Gen<T> { static class Raw<X> { } }
/** @deprecated by its comment */ class Doc<T> { }
class Out<T> { @Deprecated(since = "3", forRemoval = true) class In<X> { } @Deprecated static class Nested<X> { } @Deprecated Out(int i) { } Out() { } }
class Cap<T> { @Deprecated T field; @Deprecated int method() { return 1; } }
