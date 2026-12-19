import { Component, inject } from "@angular/core";
import { RouterOutlet } from "@angular/router";
import { ThemeService } from "./services/theme.service";
import { I18nService } from "./i18n/i18n.service";

@Component({
  selector: "app-root",
  imports: [RouterOutlet],
  templateUrl: "./app.component.html",
  styleUrl: "./app.component.scss",
})
export class AppComponent {
  // Eagerly bootstrap theme and language on app startup.
  constructor() {
    inject(ThemeService);
    inject(I18nService);
  }
}
