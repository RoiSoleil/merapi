class O<T> {
    static class I<U> {}
    static interface II<U> {}
}
class C extends O<String>.I<Missing> {}
class A extends O<String>.I<String> {}
class B implements O<String>.II<String> {}
