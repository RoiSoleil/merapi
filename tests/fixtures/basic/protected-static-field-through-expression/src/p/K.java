package p;

import r.Base;

public class K extends Base {
    static Base next() {
        System.out.print("next ");
        return new K();
    }

    static class Nested {
        Object run() {
            Object assigned = next().text = "b";
            next().text += "c";
            int before = next().count++;
            int after = ++next().count;
            next().count += 5;
            next().wide <<= 2L;
            return assigned + " " + before + " " + after;
        }
    }

    public static void main(String[] args) {
        System.out.println(new Nested().run());
        System.out.println(show());
    }
}
