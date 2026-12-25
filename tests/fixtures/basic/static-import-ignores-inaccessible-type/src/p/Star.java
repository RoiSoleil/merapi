package p;

import static q.Holder.*;

public class Star extends Thread {
    static void print() {
        System.out.println(Thread + " " + Star.class.getSuperclass().getName());
    }
}
