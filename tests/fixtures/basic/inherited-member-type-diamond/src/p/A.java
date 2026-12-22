package p;
interface I { class T { public String toString() { return "I.T"; } } }
interface J { class T { public String toString() { return "J.T"; } } }
interface Q extends I, J { }
class P implements I { }
public class A extends P implements Q {
    static class C extends P implements Q { T t = new T(); }
    public static void main(String[] a) { System.out.println(new A.T() + " " + new T() + new C().t); }
}
