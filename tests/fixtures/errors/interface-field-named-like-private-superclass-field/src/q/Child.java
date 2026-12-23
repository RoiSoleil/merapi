package q;

public class Child extends p.Base implements p.Constants {
    void assign() {
        count = 1;
        count += 2;
        this.size = 3;
        Child.size++;
        --boxed;
        new Runnable() {
            public void run() {
                count = 4;
                Child.this.size = 5;
            }
        };
    }
}
