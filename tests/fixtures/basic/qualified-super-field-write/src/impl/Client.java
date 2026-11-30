package impl;

public class Client extends base.Remoting {
    class Handler {
        String read() {
            return Client.super.open + Client.super.open;
        }

        void write() {
            Client.super.open = "w";
            Client.super.count++;
            Client.super.count += 2;
        }
    }

    public static void main(String[] args) {
        Client c = new Client();
        Handler h = c.new Handler();
        h.write();
        System.out.println(h.read() + c.count);
    }
}
