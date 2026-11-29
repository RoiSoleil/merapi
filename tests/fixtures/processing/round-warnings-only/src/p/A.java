package p;

import sun.misc.Unsafe;

@org.merapi.testproc.Gen
public class A {
    static Unsafe unsafe;

    public static void main(String[] args) {
        System.out.println(AGen.hello());
    }
}
