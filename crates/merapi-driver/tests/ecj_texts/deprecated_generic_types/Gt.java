@Deprecated(forRemoval = true) class Gen<T> { static class Raw<X> { } }
/** @deprecated by its comment */ class Doc<T> { }
class Out<T> { @Deprecated(since = "3", forRemoval = true) class In<X> { } @Deprecated static class Nested<X> { } @Deprecated Out(int i) { } Out() { } }
