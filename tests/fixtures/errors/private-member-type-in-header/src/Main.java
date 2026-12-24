class HP<Z> {}
class HA<T> extends HP<HA<T>.Inner> { private class Inner { } }
class HB<T> extends HP<HB.Inner> { private class Inner { } }
class HC extends HP<HC.Inner> { private class Inner { } }
class HD extends HP<HD.In2> { private static class In2 { } }
class HF<T extends HF.In2> { private static class In2 { } }
class HG { private static class In2<X> { } class K extends HP<In2<String>> {} static class L extends HG.In2<String> {} }
class HH extends HP<HG.In2<String>> { }
record HJ(HJ.P p) { private static class P {} }
enum HL implements C2<HL.P> { X; private static class P {} }
interface C2<T> {}
sealed class HQ permits HQ.A { private static final class A extends HQ {} }
class HZ extends HP<HZ.Prot> { protected class Prot {} class Pack {} HP<Prot> f; }
