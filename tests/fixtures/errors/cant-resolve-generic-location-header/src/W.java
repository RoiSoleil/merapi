import java.util.List;
interface I<X> {}
class W<Q extends Nope11> {}
class V<Q> implements I<Nope12> {}
class S<Q extends List<Nope13>> extends Nope14 implements I<Q> {
    Nope15 f;
}
class R<Q> implements I<R<Q>.In<Nope16>> {
    class In<Z> {}
}
