package q;

import static p.Base.T;
import static p.Base.Inner;
import p.Other.T;
import p.Other.Inner;

public class Main {
    public static void main(String[] args) {
        System.out.println(new T() + T() + Inner + new Inner().getClass().getName());
    }
}
