class StaticParam<T> {
    static class I<U> {}
    static final class FS<U> {}
    static interface II<U> {}
}
class SP1 extends StaticParam<String>.FS<String> {}
class SP2 implements StaticParam<String>.I<String> {}
class SP3 extends StaticParam<String>.II<String> {}
class SP7<T> implements StaticParam<String>.I<T.Missing> {}
class NH1 implements Missing<T.Missing> {}
class NH3 {
    Missing<A.P<Missing2>> f;
}
