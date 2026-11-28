public class S {
    sealed interface A permits B { }
    final class B implements A { }
    final class C implements A { }
    sealed class D { }
    class E extends Base { }
    static class Base { }
    sealed class F permits G { }
    class G extends F { }
    non-sealed class H { }
    sealed interface I permits J { }
    final class J { }
}
