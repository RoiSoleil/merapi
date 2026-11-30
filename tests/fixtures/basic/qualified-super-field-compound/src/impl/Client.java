package impl;

public class Client extends base.Remoting {
    class Handler {
        void write(int n) {
            Client.super.open += n;
            Client.super.open += "!";
            Client.super.count <<= 2;
            Client.super.count--;
        }
    }

    public static void main(String[] args) {
        Client c = new Client();
        c.count = 3;
        c.new Handler().write(7);
        System.out.println(c.open + " " + c.count);
    }
}
