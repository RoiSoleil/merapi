class Main implements Main.I { private interface I {} }
class A extends A.C implements Comparable<A.D> { private static class C {} private static class D {} }
