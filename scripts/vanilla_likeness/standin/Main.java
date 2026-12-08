package net.minecraft.server;

import java.io.BufferedReader;
import java.io.InputStreamReader;

/**
 * Stand-in for net.minecraft.server.Main, used ONLY to dry-run
 * reference_server.py and harness::stock's console handling where the real
 * 26.3 files are absent (see standin/dry_run.sh). It is not vanilla and
 * speaks no game protocol. Console replies copy the en_us.json texts the
 * harness waits for (commands.time.query.gametime, commands.tick.status.frozen,
 * commands.tick.step.success, commands.op.success, ...) in vanilla's log
 * layout. Unfrozen time advances every 50 ms like a 20 TPS server.
 */
public final class Main {
    private static long gameTime;
    private static boolean frozen;
    private static int pendingSteps;

    private static synchronized void log(String msg) {
        System.out.println("[00:00:00] [Server thread/INFO]: " + msg);
        System.out.flush();
    }

    public static void main(String[] args) throws Exception {
        Thread ticker = new Thread(() -> {
            while (true) {
                try { Thread.sleep(50); } catch (InterruptedException e) { return; }
                synchronized (Main.class) {
                    if (!frozen) gameTime++;
                    else if (pendingSteps > 0) { pendingSteps--; gameTime++; }
                }
            }
        });
        ticker.setDaemon(true);
        ticker.start();
        log("Starting minecraft server version 26.3 (STAND-IN, not vanilla)");
        log("Done (0.123s)! For help, type \"help\"");
        BufferedReader in = new BufferedReader(new InputStreamReader(System.in));
        String line;
        while ((line = in.readLine()) != null) {
            String[] p = line.trim().split(" ");
            if (line.equals("stop")) { log("Stopping the server"); return; }
            else if (line.equals("time query gametime")) { synchronized (Main.class) { log("The game time is " + gameTime + " tick(s)"); } }
            else if (line.equals("tick freeze")) { synchronized (Main.class) { frozen = true; } log("The game is frozen"); }
            else if (line.equals("tick unfreeze")) { synchronized (Main.class) { frozen = false; } log("The game is running normally"); }
            else if (p.length == 3 && p[0].equals("tick") && p[1].equals("step")) { synchronized (Main.class) { pendingSteps += Integer.parseInt(p[2]); } log("Stepping " + p[2] + " tick(s)"); }
            else if (line.equals("tick query")) { log("The game is " + (frozen ? "frozen" : "running normally")); }
            else if (p.length == 2 && p[0].equals("op")) { log("Made " + p[1] + " a server operator"); }
            else if (p.length == 4 && p[0].equals("setworldspawn")) { log("Set the world spawn point to " + p[1] + ", " + p[2] + ", " + p[3] + " [0.0]"); }
            else if (p.length == 3 && p[0].equals("gamerule")) { log("Game rule " + p[1] + " is now set to " + p[2]); }
            else { log("Unknown or incomplete command: " + line); }
        }
    }
}
