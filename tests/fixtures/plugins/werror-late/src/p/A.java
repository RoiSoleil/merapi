package p;

@org.merapi.testproc.Gen
public class A {
    public static void main(String[] args) {
        System.out.println(AGen.hello());
        System.out.println(BGen.hello());
    }

    void badLate() {
    }
}
