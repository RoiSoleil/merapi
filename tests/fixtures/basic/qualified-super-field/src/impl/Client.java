package impl;

public class Client extends base.Remoting {
    protected final String lock = "client-lock";

    class Handler {
        String read() {
            return Client.super.lock + " " + Client.this.lock + " " + Client.super.open;
        }
    }

    String own() {
        return Client.super.lock + " " + super.lock + " " + Client.super.open;
    }

    public static void main(String[] args) {
        Client c = new Client();
        System.out.println(c.new Handler().read());
        System.out.println(c.own());
        Runnable r = () -> System.out.println(c.new Handler().read());
        r.run();
    }
}
