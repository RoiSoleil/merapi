package p;

import org.merapi.testproc.Edit;

@Edit
public class Odd {
    private final int v = 5;

    @Edit
    void unprintable() {
        System.out.println(v);
    }

    public static void main(String[] args) {
        new Odd().unprintable();
        System.out.println(new Odd().getV());
    }
}
